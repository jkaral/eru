// The garden behind the top of the website and behind the app's dashboard (src/ui.rs serves this same file there).
// Flowers come up where the cursor is, the grass leans away from it and butterflies follow. One art pixel is 4 CSS pixels.
// It stays light: slower when nothing moves, stopped when out of sight, and one still picture for people who turn motion off.
// box: an empty element to fill. words(): the elements flowers must not grow over.
// sinks: the garden goes down while words scroll past its dark soil, so they stay readable.
function eruGarden(box, words, sinks = false) {
  const U = 4, canvas = document.createElement('canvas'), cx = canvas.getContext('2d'), calm = matchMedia('(prefers-reduced-motion: reduce)');
  Object.assign(canvas.style, { position: 'absolute', left: 0, bottom: 0, imageRendering: 'pixelated' });
  canvas.setAttribute('aria-hidden', 'true'); box.append(canvas);

  const C = (h) => { const n = parseInt(h.slice(1), 16); return (255 << 24 | (n & 255) << 16 | (n >> 8 & 255) << 8 | n >> 16) >>> 0; };
  const SKY = ['#ffffff', '#f6f9ff', '#eaf1ff', '#dfe9ff'].map(C), G = ['#0f5a40', '#11694a', '#2f9e6b', '#6cbf7a', '#9fd06a'].map(C);
  const PETAL = [['#d6315b', '#ef6a8b'], ['#1650d2', '#8fb0fa'], ['#f0782b', '#f8b070'], ['#f7a8bd', '#fbd3de']].map((p) => p.map(C));
  const HILL = C('#c3e2c8'), RIDGE = C('#d5ecd5'), YELLOW = C('#f5c02e'), NAVY = C('#0a2a8c');
  const DITHER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5].map((v) => (v + .5) / 16), dither = (x, y) => DITHER[(y & 3) * 4 + (x & 3)];
  const hash = (a, b) => { let n = Math.imul(a | 0, 374761393) + Math.imul(b | 0, 668265263) | 0; n = Math.imul(n ^ n >>> 13, 1274126177); return ((n ^ n >>> 16) >>> 0) / 4294967296; };
  const clamp = (v, a = 0, b = 1) => Math.max(a, Math.min(b, v));
  const wave = (x, s) => { const i = Math.floor(x), f = x - i; return hash(i, s) + (hash(i + 1, s) - hash(i, s)) * f * f * (3 - 2 * f); };

  let W = 0, H = 0, img, buf, still, ground, grow = [], quiet = [], stale = true, seen = false, last = 0, t = 0, moved = -1e9, held = false;
  let sink = 0, want = 0;
  let mx, my, tx, ty; // where the garden thinks the cursor is, and where it really is, as shares of the box
  const bees = [YELLOW, PETAL[0][0], PETAL[1][0]].map((c) => ({ c }));
  const put = (x, y, c) => { if (x >= 0 && y >= 0 && x < W && y < H) buf[y * W + x] = c; };
  const rect = (x, y, w, h, c) => { for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) put(x + i, y + j, c); };

  function size() {
    const w = Math.ceil(box.clientWidth / U), h = Math.ceil(box.clientHeight / U);
    stale = true;
    if (!w || !h || (w === W && h === H)) return;
    W = canvas.width = w; H = canvas.height = h; canvas.style.width = w * U + 'px'; canvas.style.height = h * U + 'px';
    img = cx.createImageData(W, H); buf = new Uint32Array(img.data.buffer);
    ground = Array.from({ length: W }, (_, x) => H - 13 - Math.round(wave(x / 60, 5) * 9));
    // What never moves is drawn once: the sky and the hill far away
    for (let x = 0; x < W; x++) {
      const far = H - 24 - Math.round(wave(x / 38 + 9, 6) * 12);
      for (let y = 0; y < H; y++) { const f = clamp((y / H - .35) * 1.3) * 3, i = Math.floor(f); buf[y * W + x] = y >= far ? (y - far < 2 ? RIDGE : HILL) : SKY[Math.min(3, i + (f - i > dither(x, y) ? 1 : 0))]; }
    }
    still = buf.slice(); grow.length = Math.ceil(W / 7); for (let i = 0; i < grow.length; i++) grow[i] ||= 0;
    if (mx === undefined) { mx = tx = .5; my = ty = .7; bees.forEach((b, i) => { b.x = W * (.3 + i * .2); b.y = H * .6; }); }
    if (calm.matches) picture();
  }

  function measure() {
    stale = false; const o = canvas.getBoundingClientRect();
    quiet = [...words()].map((e) => e.getBoundingClientRect()).filter((r) => r.width && r.bottom > o.top && r.top < o.bottom).map((r) => [(r.left - o.left) / U, (r.top - o.top) / U, (r.right - o.left) / U, (r.bottom - o.top) / U]);
    if (sinks) { const floor = box.getBoundingClientRect().bottom; want = [...words()].some((e) => { const r = e.getBoundingClientRect(); return r.width && r.bottom > floor - 26 * U && r.top < floor; }) ? 26 : 0; }
  }

  // n: how many 1/25ths of a second have passed
  function draw(n) {
    if (stale) measure();
    t += n; const after = (f) => 1 - (1 - f) ** n;
    mx += (tx - mx) * after(.28); my += (ty - my) * after(.28);
    if (sink !== want) { sink += clamp(want - sink, -3 * n, 3 * n); canvas.style.translate = `0 ${sink * U}px`; stale = true; }
    const X = mx * W, Y = my * H;
    buf.set(still);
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
    cx.putImageData(img, 0, 0);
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
  addEventListener('scroll', () => { stale = true; if (sinks && calm.matches && W) { measure(); if (sink !== want) { sink = want; canvas.style.translate = `0 ${sink * U}px`; } } }, { passive: true });
  new ResizeObserver(size).observe(box);
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen) go(); }).observe(box);
  calm.addEventListener('change', () => { if (calm.matches) picture(); else go(); });
  return () => { stale = true; if (calm.matches && W) picture(); };
}
