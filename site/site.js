// eru's website. Everything on the page reads fine without this file; it adds
// the travelling window, the crossed-out headline and the setup checklist (pixels.js draws the pixel art).
// Loader, segmented control and checklist follow affectUI's free
// components (MIT, see affectui-LICENSE.txt), rewritten without React.
const $ = (s, r = document) => r.querySelector(s), $$ = (s, r = document) => [...r.querySelectorAll(s)];
const still = matchMedia('(prefers-reduced-motion: reduce)');
const store = { get(k) { try { return localStorage.getItem(k); } catch { return null; } }, set(k, v) { try { localStorage.setItem(k, v); } catch { /* private mode */ } } };
const clamp = (n) => Math.max(0, Math.min(1, n));
document.documentElement.classList.add('js');

// Scroll: navigation pill, window size, step progress
const tabs = $$('#tabs a'), arts = tabs.map((a) => $(a.hash)), hero = $('.hero');
let queued = false;
function onScroll() {
  queued = false;
  $('#nav').classList.toggle('stuck', scrollY > 24);
  if (innerWidth > 900 && !still.matches) $('#float').style.transform = `scale(${1 - .16 * clamp(scrollY / hero.offsetHeight)})`;
  const mid = innerHeight * .5;
  let now = -1;
  arts.forEach((a, i) => { const r = a.getBoundingClientRect(), p = clamp((mid - r.top) / r.height); tabs[i].style.setProperty('--p', p > 0 && p < 1 ? p : 0); if (r.top < mid) now = i; });
  tabs.forEach((t, i) => (i === Math.max(now, 0) ? t.setAttribute('aria-current', 'true') : t.removeAttribute('aria-current')));
}
addEventListener('scroll', () => { if (!queued) { queued = true; requestAnimationFrame(onScroll); } }, { passive: true });

// On phones the window sits at the end of the hero (style.css) instead of travelling
function place() {
  if (innerWidth <= 900) $('#float').style.transform = '';
  onScroll();
}

const wait = (ms) => new Promise((r) => setTimeout(r, ms));

// "For exam week" runs through other times to use eru, from everyday to serious, and each one is crossed out by hand:
// another pen, colour, thickness and direction every time. Screen readers and anyone who asked for less motion get
// the one line in the page.
const whens = ['For a quick look', 'For homework', 'For quiz day', 'For lab reports', 'For term papers', 'For midterms', 'For exam week'], when = $('#when');
const some = (a, b) => a + Math.random() * (b - a);
// A smooth line through points, the way a hand draws it
const curve = (p) => p.slice(1).reduce((d, [x, y], i) => {
  const a = p[i - 1] || p[i], b = p[i], e = p[i + 2] || [x, y];
  return `${d}C${b[0] + (x - a[0]) / 6} ${b[1] + (y - a[1]) / 6} ${x - (e[0] - b[0]) / 6} ${y - (e[1] - b[1]) / 6} ${x} ${y}`;
}, `M${p[0]}`);
const along = (n, fn) => Array.from({ length: n + 1 }, (_, i) => fn(i / n, i));
// Each gives its strokes as [path, colour, thickness, milliseconds, opacity]. w and h are the size of the words.
const PENS = [
  // one quick bow, thicker in a second pass
  (w, h) => [.62, .57].map((y, i) => [curve(along(5, (t) => [w * (-.03 + 1.06 * t), h * (y - .16 * Math.sin(t * 3.1) + .1 * t + some(-.02, .02))])), '#1650d2', h * (.06 - i * .025), 300 - i * 90, 1]),
  // two red lines, there and back
  (w, h) => [[-.02, 1.03, .46, .52], [1.01, .03, .64, .58]].map(([a, b, y, z]) => [curve(along(4, (t) => [w * (a + (b - a) * t), h * (y + (z - y) * t + some(-.025, .025))])), '#d6315b', h * .045, 210, 1]),
  // a dense zigzag
  (w, h) => { const n = Math.round(w / h * 5); return [['M' + along(n, (t, i) => [w * (-.01 + 1.02 * t) + some(-4, 4), h * (i % 2 ? some(.72, .82) : some(.26, .38))]).join('L'), '#0a2a8c', h * .03, 560, 1]]; },
  // a marker, then a thin pen on top, right to left
  (w, h) => [[curve(along(3, (t) => [w * (-.02 + 1.04 * t), h * (.6 + some(-.03, .03))])), '#f5c02e', h * .4, 260, .6], [curve(along(6, (t) => [w * (1.02 - 1.05 * t), h * (.56 + some(-.05, .05))])), '#26282d', h * .028, 230, 1]],
  // a big cross
  (w, h) => [[[-.01, .16], [1.01, .9]], [[1, .1], [.01, .95]]].map(([a, b]) => [curve([a, [some(.4, .6), some(.44, .6)], b].map(([x, y]) => [x * w, y * h])), '#f0782b', h * .065, 230, 1]),
  // loops
  (w, h) => { const n = Math.round(w / h * 2.2); return [[curve(along(n * 8, (t) => { const a = t * n * 6.283; return [w * t + h * .2 * Math.sin(a), h * (.55 - .19 * Math.cos(a))]; })), '#2f9e6b', h * .032, 640, 1]]; },
  // short slanted strokes, one after another
  (w, h) => along(Math.round(w / h * 3), (t) => { const x = w * t; return [`M${x + h * .13} ${h * some(.22, .34)}L${x - h * .13} ${h * some(.76, .88)}`, '#8fb0fa', h * some(.03, .07), 34, 1]; }),
  // a slow wave
  (w, h) => [[curve(along(Math.round(w / h * 5), (t, i) => [w * (1.02 - 1.04 * t), h * (.57 + (i % 2 ? .08 : -.08))])), '#7a4fc0', h * .05, 430, 1]],
];
async function crossOut(pen) {
  const w = when.offsetWidth, h = when.offsetHeight, svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  const strokes = PENS[pen](w, h);
  svg.setAttribute('viewBox', `0 0 ${w} ${h}`);
  svg.innerHTML = strokes.map(([d, c, size, , see]) => `<path d="${d}" stroke="${c}" stroke-width="${size}" opacity="${see}" pathLength="1" stroke-dasharray="1 2" stroke-dashoffset="1.01"/>`).join('');
  when.append(svg);
  let at = 0;
  // The hand sets off slowly, rushes, and brakes
  await Promise.all(strokes.map(([, , , ms], i) => {
    const run = svg.children[i].animate([{ strokeDashoffset: 1.01 }, { strokeDashoffset: 0 }], { duration: ms, delay: at, easing: 'cubic-bezier(.6,.05,.25,1)', fill: 'forwards' });
    at += ms + (ms > 100 ? 40 : 0);
    return run.finished;
  }));
}
if (!still.matches) (async () => {
  let shown = false, pens = [];
  const go = async () => { while (!shown || document.hidden) await wait(300); };
  new IntersectionObserver(([e]) => { shown = e.isIntersecting; }).observe(when);
  when.setAttribute('role', 'img'); when.setAttribute('aria-label', 'For homework, quizzes, term papers and exam week');
  when.parentNode.classList.add('live');
  for (let i = 0; ; i = (i + 1) % whens.length) {
    when.textContent = whens[i]; when.className = 'in';
    await wait(850); await go();
    // Every pen once before any comes back
    if (!pens.length) pens = PENS.map((_, k) => k).sort(() => Math.random() - .5);
    await crossOut(pens.pop()); await wait(220); await go();
    when.className = 'out'; await wait(200);
  }
})();

// The two rows of logos: repeat each until it is wider than the screen, then let it run
if (!still.matches) $$('.belt').forEach((b) => {
  const one = b.firstElementChild;
  for (let i = 0; i < 3; i++) { const more = one.cloneNode(true); more.setAttribute('aria-hidden', 'true'); b.append(more); }
  b.classList.add('go');
});

// The film plays while it's on screen. Anyone who asked for less motion can press play.
const film = $('#film');
let stopped = false;
film.addEventListener('pause', () => { if (film.onscreen && !document.hidden) stopped = true; });
film.addEventListener('play', () => { stopped = false; });
new IntersectionObserver(([e]) => { film.onscreen = e.isIntersecting; if (!e.isIntersecting) film.pause(); else if (!stopped && !still.matches) film.play().catch(() => {}); }, { threshold: .5 }).observe(film);

document.addEventListener('visibilitychange', () => { if (!document.hidden && film.onscreen && !stopped && !still.matches) film.play().catch(() => {}); });

// Which computer
const seg = $('#seg'), radios = $$('button', seg);
function setOs(os, focus) {
  radios.forEach((b, i) => { const on = b.dataset.os === os; b.setAttribute('aria-checked', on); b.tabIndex = on ? 0 : -1; if (on) { seg.style.setProperty('--i', i); if (focus) b.focus(); } });
  $$('[data-for]').forEach((el) => el.classList.toggle('on', el.dataset.for === os));
}
radios.forEach((b, i) => {
  b.onclick = () => setOs(b.dataset.os);
  b.onkeydown = (e) => { const d = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]; if (d) { e.preventDefault(); setOs(radios[(i + d + 3) % 3].dataset.os, true); } };
});
const agent = navigator.userAgent;
setOs(/Mac|iPhone|iPad/.test(agent) ? 'mac' : /Linux|X11/.test(agent) && !/Android/.test(agent) ? 'linux' : 'win');

// eru can't be installed on a phone or tablet, so offer to pass the page on. iPads call themselves Macs.
if (/Android|iPhone|iPad/.test(agent) || (/Mac/.test(agent) && navigator.maxTouchPoints > 1)) {
  const url = 'https://jkaral.github.io/eru/#download', said = $('#send [role=status]');
  $('#send').hidden = false;
  $('#send button').onclick = async () => {
    if (navigator.share) {
      try { return await navigator.share({ title: 'eru', text: 'Set up eru on my computer', url }); } catch (e) { if (e.name === 'AbortError') return; }
    }
    try { await navigator.clipboard.writeText(url); said.textContent = 'Link copied'; } catch { said.textContent = 'Type this on your computer: jkaral.github.io/eru'; }
  };
}

// Checklist, remembered in this browser
const boxes = $$('#track [role=checkbox]');
let done = new Set((store.get('eru-setup') || '').split(',').filter((id) => boxes.some((b) => b.id === id)));
function track() {
  boxes.forEach((b) => b.setAttribute('aria-checked', done.has(b.id)));
  $('#n').textContent = done.size;
  $('#track').style.setProperty('--done', done.size / boxes.length);
  growPlant(done.size / boxes.length);
  $('#yay').textContent = done.size === boxes.length ? 'All set. Go ask your notes something.' : '';
  store.set('eru-setup', [...done].join(','));
}
boxes.forEach((b) => (b.onclick = () => { done.has(b.id) ? done.delete(b.id) : done.add(b.id); track(); }));

setOs($('[aria-checked=true]', seg).dataset.os); track(); place();
addEventListener('resize', place);
document.fonts?.ready.then(place);
