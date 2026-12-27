// The turning tiles behind the whole website and behind the app's dashboard (src/ui.rs serves this same file there).
// The page is laid with square tiles that each hold two quarter circles. A tile the cursor crosses turns a quarter and lights up,
// so the lines join in new ways and stay like that. One art pixel is 4 CSS pixels, one tile is 18 of them.
// The tiles belong to the page and scroll with it. Only the colours change from section to section, so the pattern never starts over.
// It stays light: only tiles that change are drawn again, and nothing runs in between. People who turn motion off get a still picture.
// box: an empty element that covers the page. words(): what the lines keep away from.
// ink: the colours to use. sections: [element, name] pairs that have other colours.
function eruTiles(box, words, { ink = 'white', sections = [] } = {}) {
  const U = 4, N = 18, SIZE = U * N, SPARE = 4, TURN = 11, calm = matchMedia('(prefers-reduced-motion: reduce)');
  const C = (h) => { const n = parseInt(h.slice(1), 16); return (255 << 24 | (n & 255) << 16 | (n >> 8 & 255) << 8 | n >> 16) >>> 0; };
  // The line at rest, its soft edge, a line that is cooling down, and the three colours of a line just turned
  const INK = {
    white: ['#dbe6ff', '#edf2ff', '#9dbcff', '#1a4bd0', '#e0557c', '#f5a02e'],
    paper: ['#d5e0f3', '#e6ecf4', '#9dbcff', '#1a4bd0', '#e0557c', '#f5a02e'],
    dark: ['#313a50', '#2a303f', '#5478b8', '#9dbcff', '#ef6a8b', '#f5c02e'],
    blue: ['#3363e2', '#2657da', '#7ea6fa', '#e3ecff', '#ffb3c6', '#f5c02e'],
    app: ['#d6dcec', '#e2e6ef', '#9dbcff', '#1650d2', '#e0557c', '#f0982b'],
  };
  for (const k in INK) INK[k] = Uint32Array.from(INK[k].map(C));
  const LINE = 0, EDGE = 1, COOL = 2, BRIGHT = [3, 3, 4, 3, 5];
  const DITHER = Array.from({ length: 64 }, (_, i) => { let v = 0; for (let b = 0; b < 3; b++) { const x = i >> b & 1, y = i >> 3 + b & 1; v |= ((x ^ y) << 1 | y) << 2 * (2 - b); } return (v + .5) / 64; });
  const hash = (a, b) => { let n = Math.imul(a, 374761393) + Math.imul(b, 668265263) | 0; n = Math.imul(n ^ n >>> 13, 1274126177); return ((n ^ n >>> 16) >>> 0) / 4294967296; };

  const canvas = document.createElement('canvas'), cx = canvas.getContext('2d');
  Object.assign(canvas.style, { position: 'absolute', left: 0, top: 0, imageRendering: 'pixelated' });
  canvas.setAttribute('aria-hidden', 'true'); box.append(canvas);

  let cols = 0, rows = 0, first = 0, img, out, texts = [], bands = [], room = new Map(), t = 0, at = null, client = null;
  const tiles = new Map(), busy = new Set(); // busy: tiles that are turning, waiting for their turn or still lit
  const tile = (i, j) => {
    const k = j * 1000 + i; let v = tiles.get(k);
    if (!v) tiles.set(k, v = { i, j, side: hash(i, j) > .5 ? 1 : 0, left: 0, p: 0, wait: 0, lit: -1e9, tone: 3, look: 0 });
    return v;
  };

  // Where words stand, in art pixels of the page. Text counts line by line, so the pattern comes close to a short last line
  function measure() {
    const o = box.getBoundingClientRect(), range = document.createRange(); texts = []; room = new Map();
    for (const e of words()) {
      range.selectNodeContents(e);
      for (const r of e.matches('svg, summary, .pill, .btn, input') ? [e.getBoundingClientRect()] : range.getClientRects()) if (r.width && r.height) texts.push([(r.left - o.left) / U, (r.top - o.top) / U, (r.right - o.left) / U, (r.bottom - o.top) / U]);
    }
    bands = sections.map(([e, name]) => { const r = e.getBoundingClientRect(); return [(r.top - o.top) / U, (r.bottom - o.top) / U, INK[name]]; });
  }
  // How strong the lines are in each pixel of a tile: gone at the words, whole a little further away. null: whole everywhere
  function space(i, j) {
    const k = j * 1000 + i; let m = room.get(k); if (m !== undefined) return m;
    const x = i * N, y = j * N, R = 9, near = texts.filter((q) => q[0] < x + N + R && q[2] > x - R && q[1] < y + N + R && q[3] > y - R);
    m = near.length ? new Float32Array(N * N) : null;
    if (m) for (let b = 0; b < N; b++) for (let a = 0; a < N; a++) {
      let d = R; for (const q of near) d = Math.min(d, Math.hypot(Math.max(q[0] - x - a, 0, x + a - q[2]), Math.max(q[1] - y - b, 0, y + b - q[3])));
      m[b * N + a] = (d - 2) / (R - 2);
    }
    room.set(k, m); return m;
  }

  const look = (v) => { const age = t - v.lit; return age < 88 ? v.tone : age < 200 ? COOL : LINE; };
  function paint(v, put = true) {
    const { i, j } = v, y0 = (j - first) * N; if (j < first || j >= first + rows || i >= cols) return;
    // It starts slowly, goes a little too far and settles
    const p = v.p, e = p ? 1 + 2.4 * (p - 1) ** 3 + 1.4 * (p - 1) ** 2 : 0, turn = (v.side + e) * Math.PI / 2, c = Math.cos(turn), s = Math.sin(turn), h = (N - 1) / 2, m = space(i, j); v.look = look(v);
    for (let b = 0; b < N; b++) {
      const y = j * N + b, colours = bands.find((q) => y >= q[0] && y < q[1])?.[2] || INK[ink];
      for (let a = 0, k = (y0 + b) * cols * N + i * N; a < N; a++, k++) {
        const u = (a - h) * c + (b - h) * s, w = (b - h) * c - (a - h) * s, d = Math.abs(Math.min(Math.hypot(u + N / 2, w + N / 2), Math.hypot(u - N / 2, w - N / 2)) - N / 2);
        out[k] = d >= 1.6 || (m && m[b * N + a] <= DITHER[(y & 7) * 8 + (i * N + a & 7)]) ? 0 : colours[v.look !== LINE ? v.look : d < 1 ? LINE : EDGE];
      }
    }
    if (put) cx.putImageData(img, 0, 0, i * N, y0, N, N);
  }
  function all() { for (let j = first; j < first + rows; j++) for (let i = 0; i < cols; i++) paint(tile(i, j), false); if (cols) cx.putImageData(img, 0, 0); }

  // The canvas is a little taller than the window and moves along in whole tiles, so scrolling itself draws nothing
  function follow(again) {
    if (!box.clientWidth) { cols = 0; return; }
    const c = Math.ceil(box.clientWidth / SIZE), r = Math.ceil(innerHeight / SIZE) + 1 + 2 * SPARE, top = Math.floor(-box.getBoundingClientRect().top / SIZE);
    if (c !== cols || r !== rows) { cols = c; rows = r; canvas.width = c * N; canvas.height = r * N; canvas.style.width = c * SIZE + 'px'; canvas.style.height = r * SIZE + 'px'; img = cx.createImageData(c * N, r * N); out = new Uint32Array(img.data.buffer); again = true; }
    if (!again && Math.abs(top - SPARE - first) < SPARE - 1) return;
    first = top - SPARE; canvas.style.top = first * SIZE + 'px'; all();
  }

  function hit(v) { v.left = Math.min(2, v.left + 1); v.lit = t; v.tone = BRIGHT[Math.floor(Math.random() * BRIGHT.length)]; busy.add(v); }
  // Every tile on the way from where the cursor was, so a quick stroke leaves no gaps
  function cross() {
    if (!client || calm.matches || !cols) return;
    const o = box.getBoundingClientRect(), to = [(client[0] - o.left) / SIZE, (client[1] - o.top) / SIZE], from = at || to, n = Math.min(60, Math.ceil(Math.hypot(to[0] - from[0], to[1] - from[1]) * 2)) || 1;
    for (let s = 1; s <= n; s++) {
      const i = Math.floor(from[0] + (to[0] - from[0]) * s / n), j = Math.floor(from[1] + (to[1] - from[1]) * s / n); if (at?.[2] === i && at?.[3] === j) continue;
      for (let b = -1; b < 2; b++) for (let a = -1; a < 2; a++) if (i + a >= 0 && i + a < cols && !(at && Math.abs(i + a - at[2]) < 2 && Math.abs(j + b - at[3]) < 2)) hit(tile(i + a, j + b));
      at = [0, 0, i, j];
    }
    at = [...to, at?.[2], at?.[3]]; go();
  }

  function step() {
    t++;
    for (const v of busy) {
      if (v.wait && !--v.wait) hit(v);
      if (v.left) { v.p += 1 / TURN; if (v.p >= .999) { v.p = 0; v.side ^= 1; v.left--; } paint(v); } else if (look(v) !== v.look) paint(v);
      if (!v.wait && !v.left && v.look === LINE) busy.delete(v);
    }
  }
  let running = false, last = 0;
  const frame = (now) => {
    if (!busy.size || !cols || calm.matches) { running = false; return; }
    const n = Math.min(5, Math.floor((now - last) / 40)); if (n) { last = n < 5 ? last + n * 40 : now; for (let i = 0; i < n; i++) step(); }
    requestAnimationFrame(frame);
  };
  function go() { if (!running && busy.size) { running = true; last = performance.now(); requestAnimationFrame(frame); } }
  // Now and then a tile in sight turns by itself, without lighting up
  setInterval(() => { if (!cols || calm.matches || document.hidden) return; const v = tile(Math.floor(Math.random() * cols), first + SPARE + Math.floor(Math.random() * (rows - 2 * SPARE))); if (!v.left) { v.left = 1; busy.add(v); go(); } }, 900);

  const point = (e) => { client = [e.clientX, e.clientY]; if (e.type === 'pointerdown' && e.pointerType !== 'mouse') at = null; cross(); };
  addEventListener('pointermove', point, { passive: true });
  addEventListener('pointerdown', (e) => {
    point(e); if (!at || calm.matches || e.target.closest?.('a, button, input, select, textarea, label, summary, video, [role=dialog]')) return;
    // A press on the page sends a wave through the tiles around it
    for (let b = -9; b <= 9; b++) for (let a = -9; a <= 9; a++) { const d = Math.hypot(a, b), i = at[2] + a; if (d > 1.5 && d < 9 && i >= 0 && i < cols) { const v = tile(i, at[3] + b); v.wait = Math.ceil(d * 1.8); busy.add(v); } }
    go();
  }, { passive: true });
  document.documentElement.addEventListener('pointerleave', () => { client = at = null; });
  addEventListener('scroll', () => { follow(); cross(); }, { passive: true }); addEventListener('resize', () => follow());
  const refresh = () => { measure(); follow(true); };
  new ResizeObserver(refresh).observe(box); document.fonts?.ready.then(refresh);
  calm.addEventListener('change', () => { for (const v of busy) { v.left = v.p = v.wait = 0; v.lit = -1e9; } busy.clear(); refresh(); });
  return refresh;
}
