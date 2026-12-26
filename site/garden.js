// The garden behind the whole website and behind the app's dashboard (src/ui.rs serves this same file there).
// Flowers come up where the cursor is, the grass leans away from it and butterflies follow. One art pixel is 4 CSS pixels.
// It stays light: slower when nothing moves, stopped when out of sight, and one still picture for people who turn motion off.
// box: an empty element to fill. words(): the elements flowers must not grow over.
// sinks: does the garden go down while those scroll past its dark soil, so they stay readable?
// tints: [element, name] pairs that show the same garden in other colours, each inside the section it belongs to.
function eruGarden(box, words, { sinks, tints = [] } = {}) {
  const U = 4, calm = matchMedia('(prefers-reduced-motion: reduce)');
  const sheet = (into, name) => {
    const canvas = document.createElement('canvas');
    Object.assign(canvas.style, { position: 'absolute', left: 0, bottom: 0, imageRendering: 'pixelated' });
    canvas.setAttribute('aria-hidden', 'true'); into.append(canvas);
    return { canvas, cx: canvas.getContext('2d'), ink: INKS[name], section: into.parentElement, shown: name === 'day' };
  };

  const C = (h) => { const n = parseInt(h.slice(1), 16); return (255 << 24 | (n & 255) << 16 | (n >> 8 & 255) << 8 | n >> 16) >>> 0; };
  // The garden is drawn in numbers, and every sheet turns those into its own colours:
  // 0 sky (4), 4 hill, 5 its edge, 6 soil and grass (5), 11 petals (4 pairs, deep and light), 19 yellow, 20 butterfly bodies, 21 stars (4)
  const HILL = 4, RIDGE = 5, G = [6, 7, 8, 9, 10], PETAL = [[11, 12], [13, 14], [15, 16], [17, 18]], YELLOW = 19, NAVY = 20, STAR = 21;
  const petals = ['#d6315b', '#ef6a8b', '#1650d2', '#8fb0fa', '#f0782b', '#f8b070', '#f7a8bd', '#fbd3de', '#f5c02e'], green = ['#0f5a40', '#11694a', '#2f9e6b', '#6cbf7a', '#9fd06a'];
  const colours = (sky, hills, grass, body, stars = sky, flowers = petals) => Uint32Array.from([...sky, ...hills, ...grass, ...flowers, body, ...stars].map(C));
  const INKS = {
    day: colours(['#ffffff', '#f6f9ff', '#eaf1ff', '#dfe9ff'], ['#c3e2c8', '#d5ecd5'], green, '#0a2a8c'),
    paper: colours(['#f6f7f3', '#f3f5ee', '#eef3e6', '#e6efdc'], ['#c6dfbe', '#d8e8cd'], green, '#0a2a8c'),
    night: colours(['#1b1e28', '#1f2331', '#242b40', '#2a3452'], ['#2a3d52', '#345069'], ['#0b2b28', '#0e372f', '#175544', '#23705a', '#4a9a6c'], '#dfe8ff', ['#dfe8ff', '#dfe8ff', '#8fb0fa', '#8fb0fa']),
    blue: colours(['#1a4bd0', '#1a4bd0', '#1f51d6', '#2659df'], ['#2f64e6', '#4377f0'], ['#0a2a8c', '#0c309c', '#113db8', '#3a70e8', '#7ea6fa'], '#dfe8ff', ['#8fb0fa', '#8fb0fa', '#9dbcff', '#9dbcff'], petals.map((p) => (p === '#1650d2' ? '#dfe8ff' : p))),
  };
  const DITHER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5].map((v) => (v + .5) / 16), dither = (x, y) => DITHER[(y & 3) * 4 + (x & 3)];
  const hash = (a, b) => { let n = Math.imul(a | 0, 374761393) + Math.imul(b | 0, 668265263) | 0; n = Math.imul(n ^ n >>> 13, 1274126177); return ((n ^ n >>> 16) >>> 0) / 4294967296; };
  const clamp = (v, a = 0, b = 1) => Math.max(a, Math.min(b, v));
  const wave = (x, s) => { const i = Math.floor(x), f = x - i; return hash(i, s) + (hash(i + 1, s) - hash(i, s)) * f * f * (3 - 2 * f); };

  const sheets = [sheet(box, 'day'), ...tints.map(([e, name]) => sheet(e, name))];
  let W = 0, H = 0, buf, still, ground, grow = [], stars = [], quiet = [], stale = true, seen = false, last = 0, t = 0, moved = -1e9, held = false;
  let sink = 0, passing = false, passed = -1e9;
  let mx, my, tx, ty; // where the garden thinks the cursor is, and where it really is, as shares of the box
  const bees = [YELLOW, PETAL[0][0], PETAL[1][0]].map((c) => ({ c }));
  const put = (x, y, c) => { if (x >= 0 && y >= 0 && x < W && y < H) buf[y * W + x] = c; };
  const rect = (x, y, w, h, c) => { for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) put(x + i, y + j, c); };

  function size() {
    const w = Math.ceil(box.clientWidth / U), h = Math.ceil(box.clientHeight / U);
    stale = true;
    if (!w || !h || (w === W && h === H)) return;
    W = w; H = h; buf = new Uint8Array(W * H);
    for (const s of sheets) { s.canvas.width = W; s.canvas.height = H; s.canvas.style.width = W * U + 'px'; s.canvas.style.height = H * U + 'px'; s.img = s.cx.createImageData(W, H); s.out = new Uint32Array(s.img.data.buffer); }
    ground = Array.from({ length: W }, (_, x) => H - 13 - Math.round(wave(x / 60, 5) * 9));
    // What never moves is drawn once: the sky and the hill far away
    for (let x = 0; x < W; x++) {
      const far = H - 24 - Math.round(wave(x / 38 + 9, 6) * 12);
      for (let y = 0; y < H; y++) { const f = clamp((y / H - .35) * 1.3) * 3, i = Math.floor(f); buf[y * W + x] = y >= far ? (y - far < 2 ? RIDGE : HILL) : Math.min(3, i + (f - i > dither(x, y) ? 1 : 0)); }
    }
    // Stars have the colour of the sky until it is night
    stars = [];
    if (tints.length) for (let b = 0; b * 17 < H; b++) for (let a = 0; a * 23 < W; a++) { const x = a * 23 + Math.floor(hash(a, b + 60) * 20), y = b * 17 + Math.floor(hash(a + 70, b) * 14); if (x < W && y < H && buf[y * W + x] < 4) stars.push([x, y]); }
    still = buf.slice(); grow.length = Math.ceil(W / 7); for (let i = 0; i < grow.length; i++) grow[i] ||= 0;
    if (mx === undefined) { mx = tx = .5; my = ty = .7; bees.forEach((b, i) => { b.x = W * (.3 + i * .2); b.y = H * .6; }); }
    if (calm.matches) picture();
  }

  function measure() {
    stale = false; const o = sheets[0].canvas.getBoundingClientRect(), floor = box.getBoundingClientRect().bottom;
    quiet = []; passing = false;
    for (const e of words()) {
      const r = e.getBoundingClientRect(); if (!r.width || r.bottom < o.top || r.top > o.bottom) continue;
      quiet.push([(r.left - o.left) / U, (r.top - o.top) / U, (r.right - o.left) / U, (r.bottom - o.top) / U]);
      if (sinks && r.bottom > floor - 26 * U && r.top < floor) passing = true;
    }
    for (const s of sheets.slice(1)) { const r = s.section.getBoundingClientRect(); s.shown = r.bottom > 0 && r.top < innerHeight; }
  }
  const lower = (by) => { sink = by; for (const s of sheets) s.canvas.style.translate = `0 ${sink * U}px`; };
  // Each sheet that can be seen gets the same garden in its own colours
  const show = () => { for (const { shown, out, ink, cx, img } of sheets) if (shown) { for (let i = 0; i < out.length; i++) out[i] = ink[buf[i]]; cx.putImageData(img, 0, 0); } };

  // n: how many 1/25ths of a second have passed
  function draw(n) {
    if (stale) measure();
    t += n; const after = (f) => 1 - (1 - f) ** n;
    mx += (tx - mx) * after(.28); my += (ty - my) * after(.28);
    // It comes back up a moment after the last words are gone, so it doesn't bob with every line
    if (passing) passed = t;
    const want = t - passed < 20 ? 26 : 0;
    if (sink !== want) { lower(sink + clamp(want - sink, -3 * n, 3 * n)); stale = true; }
    const X = mx * W, Y = my * H;
    buf.set(still);
    for (const [x, y] of stars) if (!quiet.some((q) => x > q[0] - 3 && x < q[2] + 3 && y > q[1] - 3 && y < q[3] + 3)) buf[y * W + x] += STAR;
    grow.forEach((v, i) => {
      const x = i * 7 + Math.floor(hash(i, 1) * 5); if (x >= W) return;
      const near = Math.exp(-((x - X) ** 2) / 1500), base = ground[x], goal = clamp(near * (.55 + hash(i, 2) * .5) * (.55 + .75 * clamp(my)) + hash(i, 3) * .13);
      // Words above leave this much room
      const roof = quiet.reduce((m, q) => (x > q[0] - 9 && x < q[2] + 9 ? Math.max(m, q[3] + 7 + Math.floor(hash(i, 6) * 12)) : m), 0);
      v = grow[i] += (goal - v) * after(goal > v ? .16 : .05);
      const tall = Math.max(0, Math.min(Math.round(v * 62), Math.floor(base - roof))), lean = Math.sin(t * .05 + x * .06) * 1.5 + clamp((X - x) / 14, -3, 3) * near;
      let hx = x, hy = base;
      for (let k = 0; k < tall; k++) {
        hx = Math.round(x + lean * (k / 30) ** 2 * 1.3); hy = base - k; put(hx, hy, G[1]);
        if (k > 5 && k % 8 === 4 && tall - k > 5) { const s = k % 16 === 4 ? 1 : -1; rect(s > 0 ? hx + 1 : hx - 3, hy - 1, 3, 2, G[2]); put(hx + s * 4, hy - 2, G[3]); }
      }
      if (tall > 12) {
        // The side of the flower that faces the cursor is the light one
        const [deep, light] = PETAL[Math.floor(hash(i, 4) * 4)], r = tall > 30 ? 3 : 2;
        for (let b = -r; b <= r; b++) for (let a = -r; a <= r; a++) { const d = Math.hypot(a, b); if (d < r + .5) put(hx + a, hy + b, d < 1.2 ? YELLOW : a * (X - hx) + b * (Y - hy) > 0 ? light : deep); }
      } else if (tall > 3) rect(hx - 1, hy - 1, 3, 2, G[3]);
    });
    for (let x = 0; x < W; x++) for (let y = ground[x]; y < H; y++) put(x, y, G[y - ground[x] < 4 ? 2 : dither(x, y) < (y - ground[x]) / 16 ? 0 : 1]);
    for (let i = 0; i < W * .9; i++) {
      const x = Math.floor(i / .9), h = 4 + Math.floor(hash(i, 8) * 8), d = x - X, near = Math.exp(-d * d / 700), bend = Math.sin(t * .06 - x * .05) * 1.6 + Math.sign(d) * near * 7;
      const tone = near > .35 ? G[4] : G[hash(i, 9) > .72 ? 3 : 2];
      for (let k = 0; k < h; k++) put(Math.round(x + bend * (k / h) ** 2), ground[x] + 2 - k, k < 2 ? G[2] : tone);
    }
    bees.forEach((b, i) => {
      const a = t * .045 + i * 2.1; b.x += clamp((X + Math.cos(a) * (17 + i * 7) - b.x) * after(.1), -4 * n, 4 * n); b.y += clamp((Y + Math.sin(a * 1.6) * 11 - 5 - b.y) * after(.1), -4 * n, 4 * n);
      const x = Math.round(b.x), y = Math.round(b.y);
      if (quiet.some((q) => x > q[0] - 5 && x < q[2] + 5 && y > q[1] - 5 && y < q[3] + 5)) return;
      rect(x, y, 1, 3, NAVY);
      const open = Math.floor((t + i * 3) / 4) % 2;
      for (const s of [-1, 1]) if (open) { rect(s > 0 ? x + 1 : x - 3, y - 2, 3, 3, b.c); rect(s > 0 ? x + 1 : x - 2, y + 1, 2, 2, b.c); } else rect(x + s, y - 2, 1, 4, b.c);
    });
    show();
  }
  const picture = () => { for (let i = 0; i < 40; i++) draw(1); };

  let running = false;
  const frame = (now) => {
    if (!seen || !W || calm.matches) { running = false; return; }
    const quietFor = now - moved, wait = quietFor < 4000 ? 40 : 100;
    if (now - last >= wait - 4) {
      // Nobody is pointing at it (yet): it wanders by itself, the way it does on a phone
      if (!held && quietFor > 3000) { tx = .5 + Math.sin(now / 5200) * .2 + Math.sin(now / 1900) * .05; ty = .72 + Math.sin(now / 3100) * .1; }
      draw(clamp(Math.round((now - last) / 40), 1, 5)); last = now;
    }
    requestAnimationFrame(frame);
  };
  const go = () => { if (!running) { running = true; requestAnimationFrame(frame); } };

  const point = (e) => { const r = box.getBoundingClientRect(); if (!r.width) return; tx = (e.clientX - r.left) / r.width; ty = clamp((e.clientY - r.top) / r.height, 0, 1.2); held = e.pointerType === 'mouse'; moved = performance.now(); };
  addEventListener('pointermove', point, { passive: true }); addEventListener('pointerdown', point, { passive: true });
  document.documentElement.addEventListener('pointerleave', () => { held = false; });
  addEventListener('scroll', () => { stale = true; if (calm.matches && W) { measure(); lower(passing ? 26 : 0); measure(); draw(0); } }, { passive: true });
  new ResizeObserver(size).observe(box);
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen) go(); }).observe(box);
  calm.addEventListener('change', () => { if (calm.matches) picture(); else go(); });
  return () => { stale = true; if (calm.matches && W) picture(); };
}
