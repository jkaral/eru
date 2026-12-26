// The pixel art: a plant that grows with the setup checklist, and the scene that
// shows eru being connected. Colours and plants are the ones in the app (src/ui.html).
// The scene follows the pixelcore skill's rules: one pixel size, whole-pixel moves in held steps.
const INK = { n: '#0a2a8c', b: '#1650d2', s: '#8fb0fa', i: '#dfe8ff', w: '#ffffff', g: '#2f9e6b', d: '#11694a', l: '#9fd06a', y: '#f5c02e', o: '#f0782b', r: '#d6315b', p: '#f7a8bd', t: '#a4552e', u: '#c9713f' };
const POT = '...tttttttttt...|...uuuuuuuuuu...|....uuuuuuuu....|....uuuuuuuu....|.....tttttt.....', GAP = '................|';
const GROW = [
  GAP.repeat(11) + POT,
  GAP.repeat(8) + '......l.........|......ll........|.......d........|' + POT,
  GAP.repeat(6) + '.....ll..ll.....|....lllg.gll....|......lggl......|.......d........|.......d........|' + POT,
  GAP.repeat(3) + '......gg........|.....gggg.......|.gg..gggg..gg...|.gggg.gg.gggg....|..gggg.d.ggg....|....ggddgg......|.......d........|.......dd.......|' + POT,
  '................|......gg........|.....gggg..gg...|..gg.gggg.gggg..|.gggg.gg..gggg..|.ggggg.g.gggg...|..ggggdgdgg.....|....ggddg.......|......dd........|.......dd.......|.......dd.......|' + POT,
  '......ppp.......|.....prrrp..pp..|.....pryrp.pyyp.|.....prrrp.pyyp.|..gg..ppp...pp..|.gggg..g...gg...|..gggg.g..gggg..|....gggg.ggg....|......dggg......|.......dd.......|.......dd.......|' + POT,
];
const PAGE = 'nnnnnn..|nwwwwnn.|nwwwwwwn|nwsssswn|nwwwwwwn|nwssswwn|nwwwwwwn|nwsssswn|nnnnnnnn';
const REPLY = '.nnnnnnnn.|nyyyyyyyyn|nynynynyyn|nyyyyyyyyn|.nnnyynnn.|...nyn....|...nn.....';
const FLOWERS = [{}, { p: '#ffe08a', r: '#f0782b' }, { p: '#dfe8ff', r: '#1650d2' }, { p: '#ffffff', r: '#f7a8bd' }, { p: '#d9c2f5', r: '#7a4fc0' }];

const spots = (art) => art.split('|').flatMap((row, y) => [...row].flatMap((c, x) => (c === '.' ? [] : [[c, x, y]])));
const svgArt = (art) => spots(art).map(([c, x, y]) => `<path fill="${INK[c]}" d="M${x} ${y}h1v1h-1z"/>`).join('');
// Called by the setup checklist in site.js
const growPlant = (part) => { document.querySelector('#grow').innerHTML = svgArt(GROW[Math.round(part * 5)]); };

(() => {
  const U = 4; // one art pixel, in CSS pixels
  const box = document.querySelector('#beam'), canvas = box.querySelector('canvas'), cx = canvas.getContext('2d');
  const hand = box.querySelector('.hand-px'), mark = box.querySelector('.mark'), stop = box.querySelector('button');
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  const picture = (art, ink = INK) => {
    const rows = art.split('|'), c = document.createElement('canvas'), x = c.getContext('2d');
    c.width = rows[0].length; c.height = rows.length;
    spots(art).forEach(([k, px, py]) => { x.fillStyle = ink[k]; x.fillRect(px, py, 1, 1); });
    return c;
  };
  const page = picture(PAGE), reply = picture(REPLY), plants = FLOWERS.map((f) => GROW.map((g) => picture(g, { ...INK, ...f })));
  const cloud = picture('.......wwwww..........|.....wwwwwwwww..wwww..|..wwwwwwwwwwwwwwwwwww.|wwwwwwwwwwwwwwwwwwwwww|.iiiiiiiiiiiiiiiiiiii.');
  let W, H, back, notes, apps, gone = [], tale, tick = 0, wide = 0, seen = false, held = false;

  // Every cell of a cable that only turns at right angles
  const cable = (pts) => {
    const out = [];
    pts.slice(1).forEach(([x, y], i) => {
      let [a, b] = pts[i];
      while (a !== x || b !== y) { out.push([a, b]); a += Math.sign(x - a); b += Math.sign(y - b); }
    });
    return out;
  };

  // Sky in dithered steps, hills and grass: painted once per size
  function paintBack() {
    back = document.createElement('canvas'); back.width = W; back.height = H;
    const x = back.getContext('2d'), sky = ['#8fb0fa', '#a3c0fc', '#b8cffd', '#cdddfe', '#dfe8ff'], bayer = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
    const put = (c, px, py, h = 1) => { x.fillStyle = c; x.fillRect(px, py, 1, h); };
    for (let py = 0; py < H; py++) for (let px = 0; px < W; px++) {
      const at = py / H * (sky.length - 1), step = Math.floor(at);
      put(sky[Math.min(sky.length - 1, step + (at - step > (bayer[(py % 4) * 4 + px % 4] + .5) / 16 ? 1 : 0))], px, py);
    }
    for (let px = 0; px < W; px++) {
      const far = Math.round(H - 19 + 5 * Math.sin(px / 23) + 3 * Math.sin(px / 9 + 2)), near = Math.round(H - 11 + 3 * Math.sin(px / 31 + 4) + 1.5 * Math.sin(px / 13));
      put('#7f9fe8', px, far, H); put('#6fbd84', px, near, H); put('#9fd06a', px, near);
      put('#2f9e6b', px, H - 4, 4); if ((px * 7) % 11 < 3) put('#2f9e6b', px, H - 5);
      put('#11694a', px, H - 1);
    }
  }

  // Where things are, taken from the real tiles
  function measure() {
    const o = box.getBoundingClientRect(), up = innerWidth <= 560;
    const at = (el) => {
      const r = el.getBoundingClientRect(), q = (n) => Math.round(n / U);
      return { l: q(r.left - o.left), r: q(r.right - o.left), t: q(r.top - o.top), b: q(r.bottom - o.top), x: q(r.left - o.left + r.width / 2), y: q(r.top - o.top + r.height / 2) };
    };
    W = canvas.width = Math.ceil(o.width / U); H = canvas.height = Math.ceil(o.height / U);
    canvas.style.width = W * U + 'px'; canvas.style.height = H * U + 'px';
    const m = at(mark), [left, right] = [...box.querySelectorAll('ul')].map((ul) => [...ul.children].filter((li) => li.offsetWidth));
    const join = (a, b) => { const h = Math.round((up ? a.y + b.y : a.x + b.x) / 2); return cable(up ? [[a.x, a.y], [a.x, h], [b.x, h], [b.x, b.y]] : [[a.x, a.y], [h, a.y], [h, b.y], [b.x, b.y]]); };
    const mid = { x: m.x, y: m.y };
    notes = left.map((el) => { const t = at(el); return { el, way: join(up ? { x: t.x, y: t.b - 1 } : { x: t.r - 1, y: t.y }, up ? { x: mid.x, y: m.t + 1 } : { x: m.l + 1, y: mid.y }) }; });
    apps = right.map((el, i) => { const t = at(el); return { el, t, way: join(up ? { x: mid.x, y: m.b - 1 } : { x: m.r - 1, y: mid.y }, up ? { x: t.x, y: t.t + 1 } : { x: t.l + 1, y: t.y }), on: 0, size: 0, plant: Math.round(W * (i + 1) / (right.length + 1)) - 8 }; });
    paintBack();
  }

  const connect = (a, yes) => { a.el.classList.toggle('on', yes); };
  const nudge = (el) => { el.classList.add('hit'); gone.push({ el, left: 3 }); };
  const drop = (x, y) => { hand.style.translate = `${x * U}px ${y * U}px`; };

  // The story, one step per yield: click an app, its cable plugs in, its plant grows. Then pages and answers keep moving.
  function* story() {
    let from = [Math.round(W / 2) + 6, H - 30], n = 0;
    const rest = function* (k) { while (k--) yield; };
    const send = (pick) => { const s = notes[n++ % notes.length]; gone.push({ way: s.way, art: page, i: 0, end: () => { nudge(mark); if (pick) gone.push({ way: pick.way, art: reply, i: 0, end: () => nudge(pick.el) }); } }); };
    drop(...from); hand.classList.add('on');
    yield* rest(8);
    for (const a of apps) {
      const to = [a.t.r - 12, a.t.b - 6];
      for (let k = 1; k <= 12; k++) { const p = 1 - (1 - k / 12) ** 3; drop(Math.round(from[0] + (to[0] - from[0]) * p), Math.round(from[1] + (to[1] - from[1]) * p)); yield; }
      from = to; yield* rest(3);
      hand.classList.add('press'); nudge(a.el); yield* rest(4); hand.classList.remove('press');
      while (a.on < a.way.length) { a.on = Math.min(a.way.length, a.on + 5); yield; }
      connect(a, true); send(a);
      for (a.size = 1; a.size < 5; a.size++) yield* rest(3);
      yield* rest(5);
    }
    hand.classList.remove('on');
    for (let k = 0; ; k = (k + 2) % apps.length) { yield* rest(24); send(apps[k]); }
  }

  function step() {
    tick++; tale.next();
    gone = gone.filter((g) => {
      if (g.el) { if (--g.left > 0) return true; g.el.classList.remove('hit'); return false; }
      g.i += 2; if (g.i < g.way.length) return true;
      queueMicrotask(g.end); return false;
    });
    draw();
  }
  function draw() {
    cx.drawImage(back, 0, 0);
    [[.08, 5], [.46, 13], [.8, 3]].forEach(([x, y], i) => cx.drawImage(cloud, (Math.floor(W * x) + Math.floor(tick / (9 + i * 4))) % (W + 24) - 24, y));
    const line = (cells, top, low) => { cx.fillStyle = low; cells.forEach(([x, y]) => cx.fillRect(x, y + 1, 2, 1)); cx.fillStyle = top; cells.forEach(([x, y]) => cx.fillRect(x, y, 2, 1)); };
    apps.forEach((a) => { cx.fillStyle = '#ffffff'; a.way.forEach(([x, y], i) => { if (i % 5 < 2) cx.fillRect(x, y, 1, 1); }); });
    notes.forEach((s) => line(s.way, INK.b, INK.n));
    apps.forEach((a) => {
      if (!a.on) return;
      line(a.way.slice(0, a.on), INK.b, INK.n);
      if (a.on < a.way.length) { const [x, y] = a.way[a.on - 1]; cx.fillStyle = INK.n; cx.fillRect(x - 1, y - 1, 4, 4); cx.fillStyle = INK.y; cx.fillRect(x, y, 2, 2); }
    });
    apps.forEach((a, i) => cx.drawImage(plants[i % plants.length][a.size], a.plant, H - 19));
    gone.forEach((g) => { if (g.way) { const [x, y] = g.way[g.i]; cx.drawImage(g.art, x - (g.art.width >> 1), y - (g.art.height >> 1)); } });
  }

  function reset() {
    gone.forEach((g) => g.el?.classList.remove('hit')); gone = [];
    hand.classList.remove('on', 'press');
    measure(); apps.forEach((a) => connect(a, false));
    // Less motion: show how it ends
    if (calm.matches) apps.forEach((a) => { a.on = a.way.length; a.size = 5; connect(a, true); });
    stop.hidden = calm.matches;
    tale = story(); draw();
  }

  let last = 0, running = false;
  function frame(now) {
    if (!seen || held || calm.matches) { running = false; return; }
    if (now - last >= 48) { last = now; step(); }
    requestAnimationFrame(frame);
  }
  const play = () => { if (!running) { running = true; requestAnimationFrame(frame); } };
  stop.onclick = () => { held = !held; box.classList.toggle('held', held); stop.setAttribute('aria-label', held ? 'Play the animation' : 'Pause the animation'); play(); };
  // It starts from the beginning each time it comes back on screen, unless someone paused it
  new IntersectionObserver(([e]) => { if (e.isIntersecting && !seen && !held) reset(); seen = e.isIntersecting; play(); }, { threshold: .25 }).observe(box);
  new ResizeObserver(() => { if (box.offsetWidth !== wide) { wide = box.offsetWidth; reset(); } }).observe(box);
  calm.addEventListener('change', () => { reset(); play(); });
  reset();
})();
