// The pixel art: the living e in the corner, a plant that grows with the setup checklist,
// and the scene where people plug AI apps into eru themselves. Colours and plants are the ones in the app (src/ui.html).
// It follows the pixelcore skill's rules: one pixel size, whole-pixel moves in held steps.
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

const calm = matchMedia('(prefers-reduced-motion: reduce)');

// The e never sits still: it is written, shines, hops, falls apart and changes colour, forever.
// Anyone who asked for less motion gets the plain one in the page.
(() => {
  const E = ['.......wwwwww...', '......wwwwwwww..', '....wwwwwwwwwww.', '...wwwwww..wwwww', '..wwwww......www', '..wwww.......www', '.wwww........www', '.wwwwwwwwwwwwwww', '.wwwwwwwwwwwwwww', 'wwwwwwwwwwwwwww.', 'wwww........w...', 'wwww......wwww..', '.wwwwwwwwwwwww..', '.wwwwwwwwwww....', '...wwwwwww......'];
  const home = document.querySelector('.brand'), flat = home?.querySelector('svg'), N = 20;
  if (!home || calm.matches) return;
  const c = document.createElement('canvas'), x = c.getContext('2d'), blue = '#1a4bd0';
  c.width = c.height = N; c.setAttribute('aria-hidden', 'true'); flat.replaceWith(c);
  // In the order a pen would write it: the bar first, then around to the left
  const turn = (a, b) => (Math.atan2(7.5 - b, a - 8) + 6.283) % 6.283;
  const bits = E.flatMap((row, b) => [...row].flatMap((k, a) => (k === '.' ? [] : [{ a, b, at: b > 6 && b < 10 ? a / 15 : 1.2 + turn(a, b) }]))).sort((p, q) => p.at - q.at);
  const nav = home.closest('.nav');
  const draw = (fn) => { x.clearRect(0, 0, N, N); const plain = nav.classList.contains('dim') ? '#ffffff' : blue; bits.forEach((p, i) => { const [dx, dy, ink] = fn(p, i) || [0, 99]; x.fillStyle = !ink || ink === blue ? plain : ink; x.fillRect(Math.round(2 + p.a + dx), Math.round(3 + p.b + dy), 1, 1); }); };
  const ACTS = {
    *write() { for (let n = 0; n <= bits.length + 6; n += 5) { draw((p, i) => i < n && [0, 0, i > n - 8 ? '#f5c02e' : blue]); yield; } },
    *shine() { for (let n = -4; n < 34; n += 2) { draw((p) => [0, 0, Math.abs(p.a + p.b - n) < 2 ? '#dfe8ff' : Math.abs(p.a + p.b - n) < 4 ? '#8fb0fa' : blue]); yield; } },
    *hop() { for (const [y, flat] of [[0, 1], [0, 1], [-2, 0], [-3, 0], [-3, 0], [-2, 0], [0, 1], [0, 0], [-1, 0], [0, 0]]) { draw((p) => [0, flat && p.b < 7 ? y + 1 : y]); yield; } },
    *burst() { const to = bits.map((p) => [(p.a - 8) * (.3 + Math.random()), (p.b - 7) * (.3 + Math.random())]); for (let n = 0; n <= 20; n++) { const f = Math.sin(n / 20 * Math.PI); draw((p, i) => [to[i][0] * f, to[i][1] * f, f > .5 && i % 5 === 0 ? '#f0782b' : blue]); yield; } },
    *paint() { const inks = ['#2f9e6b', '#f5c02e', '#f0782b', '#d6315b', '#1a4bd0']; for (let n = 0; n < 32; n += 1) { draw((p) => { const k = Math.floor((n - p.a) / 3); return [0, 0, k < 0 ? blue : inks[Math.min(k, 4)]]; }); yield; } },
    *wave() { for (let n = 0; n < 26; n++) { draw((p) => [0, Math.sin(n / 2 - p.a / 2.5) * 1.4]); yield; } },
  };
  const order = ['write', 'shine', 'hop', 'paint', 'wave', 'burst', 'shine'];
  const play = (function* () { for (let i = 0; ; i = (i + 1) % order.length) { yield* ACTS[order[i]](); draw(() => [0, 0]); yield; yield; yield; } })();
  let last = 0;
  const frame = (now) => { if (now - last > 65) { last = now; play.next(); } requestAnimationFrame(frame); };
  requestAnimationFrame(frame);
})();

(() => {
  if (!document.querySelector('#beam')) return;
  const U = 4; // one art pixel, in CSS pixels
  const box = document.querySelector('#beam'), canvas = box.querySelector('canvas'), cx = canvas.getContext('2d');
  const hand = box.querySelector('.hand-px'), mark = box.querySelector('.mark'), said = document.querySelector('#said');
  const picture = (art, ink = INK) => {
    const rows = art.split('|'), c = document.createElement('canvas'), x = c.getContext('2d');
    c.width = rows[0].length; c.height = rows.length;
    spots(art).forEach(([k, px, py]) => { x.fillStyle = ink[k]; x.fillRect(px, py, 1, 1); });
    return c;
  };
  const page = picture(PAGE), reply = picture(REPLY), plants = FLOWERS.map((f) => GROW.map((g) => picture(g, { ...INK, ...f })));
  const cloud = picture('.......wwwww..........|.....wwwwwwwww..wwww..|..wwwwwwwwwwwwwwwwwww.|wwwwwwwwwwwwwwwwwwwwww|.iiiiiiiiiiiiiiiiiiii.');
  const [left, right] = [...box.querySelectorAll('ul')].map((ul) => [...ul.querySelectorAll('button')].map((el) => ({ el, name: el.textContent })));
  // want: what the person chose. on: how many cells of the cable are plugged in so far. size: how far its plant has grown
  right.forEach((a) => Object.assign(a, { want: false, on: 0, size: 0 }));
  const notes = left, apps = right;
  let W, H, back, gone = [], tick = 0, wide = 0, seen = false, touched = false, turnOf = 0;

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
    const m = at(mark), li = (o) => at(o.el.parentNode);
    const join = (a, b) => { const h = Math.round((up ? a.y + b.y : a.x + b.x) / 2); return cable(up ? [[a.x, a.y], [a.x, h], [b.x, h], [b.x, b.y]] : [[a.x, a.y], [h, a.y], [h, b.y], [b.x, b.y]]); };
    const mid = { x: m.x, y: m.y };
    notes.forEach((s) => { const t = li(s); s.way = join(up ? { x: t.x, y: t.b - 1 } : { x: t.r - 1, y: t.y }, up ? { x: mid.x, y: m.t + 1 } : { x: m.l + 1, y: mid.y }); });
    apps.forEach((a, i) => {
      const t = a.t = li(a);
      // On phones the second row hangs in the gaps of the first, so its cables run between those tiles
      const from = up ? { x: mid.x, y: m.b - 1 } : { x: m.r - 1, y: mid.y }, first = up ? li(apps[0]).t : 0, h = Math.round((from.y + first) / 2);
      a.way = up ? cable([[from.x, from.y], [from.x, h], [t.x, h], [t.x, t.t + 1]]) : join(from, { x: t.l + 1, y: t.y });
      a.on = a.want ? a.way.length : 0; a.plant = Math.round(W * (i + 1) / (apps.length + 1)) - 8;
    });
    gone = gone.filter((g) => g.el);
    paintBack();
  }

  const nudge = (el) => { el.classList.add('hit'); gone.push({ el, left: 3 }); };
  const drop = (x, y) => { hand.style.translate = `${x * U}px ${y * U}px`; };
  const live = () => apps.filter((a) => a.want && a.on === a.way.length);
  // A page goes into eru, and an answer comes out to one of the connected apps
  const send = (s, to) => gone.push({ way: s.way, art: page, i: 0, end: () => {
    nudge(mark);
    const all = live(), a = to?.want ? to : all[turnOf++ % all.length];
    if (a) gone.push({ way: a.way, art: reply, i: 0, app: a, end: () => nudge(a.el) });
  } });

  const ASK = ['What did I study this week?', 'Quiz me on the pages I marked with ??', 'Explain this the way I wrote it down.', 'What haven’t I looked at in a while?', 'Make flashcards from my last lesson.'];
  function say(a) {
    const n = apps.filter((b) => b.want).length;
    said.textContent = n === apps.length ? 'Everything is plugged in. Now do it with your own notes.'
      : a.want ? `${a.name} can read your notes now. You could ask it: “${ASK[apps.indexOf(a)]}”`
        : n ? `${a.name} is unplugged, so it can’t see your notes any more.` : 'Nothing is plugged in, so no AI app can see your notes.';
  }
  const firstTouch = () => { touched = true; hand.classList.remove('on'); };
  apps.forEach((a) => (a.el.onclick = () => {
    firstTouch(); a.want = !a.want;
    a.el.setAttribute('aria-pressed', a.want);
    if (!a.want) { a.el.classList.remove('on'); gone = gone.filter((g) => g.app !== a); }
    say(a);
    if (calm.matches) { a.on = a.want ? a.way.length : 0; a.size = a.want ? 5 : 0; a.el.classList.toggle('on', a.want); draw(); } else play();
  }));
  notes.forEach((s) => (s.el.onclick = () => {
    firstTouch();
    const n = apps.filter((a) => a.want).length;
    said.textContent = n ? `A page from ${s.name} goes into eru, and an answer goes to your AI app.` : `eru has read a page from ${s.name}. Now plug in an AI app to use it.`;
    if (!calm.matches) { send(s); play(); }
  }));

  function step() {
    tick++;
    apps.forEach((a) => {
      const full = a.way.length;
      if (a.want && a.on < full) { a.on = Math.min(full, a.on + 6); if (a.on === full) { a.el.classList.add('on'); nudge(a.el); send(notes[turnOf % notes.length], a); } }
      if (!a.want && a.on) a.on = Math.max(0, a.on - 9);
      if (tick % 3 === 0) { if (a.want && a.on === full && a.size < 5) a.size++; else if (!a.want && a.size) a.size--; }
    });
    if (tick % 26 === 0 && live().length) send(notes[(tick / 26) % notes.length]);
    // Until someone presses something, a hand shows where
    if (!touched) { const t = apps[0].t, press = tick % 30 < 4; hand.classList.add('on'); drop(t.r - 13, t.b - 6 + (press ? 1 : 0)); if (tick % 30 === 0) nudge(apps[0].el); }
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

  const place = () => { measure(); draw(); };

  let last = 0, running = false;
  function frame(now) {
    if (!seen || calm.matches) { running = false; return; }
    if (now - last >= 48) { last = now; step(); }
    requestAnimationFrame(frame);
  }
  const play = () => { if (!running) { running = true; requestAnimationFrame(frame); } };
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen) play(); }, { threshold: .1 }).observe(box);
  new ResizeObserver(() => { if (box.offsetWidth !== wide) { wide = box.offsetWidth; place(); } }).observe(box);
  calm.addEventListener('change', () => { place(); play(); });
  place();
})();
