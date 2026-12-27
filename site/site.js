// eru's website. Everything on the page reads fine without this file; it adds
// the travelling window and the setup checklist (pixels.js draws the pixel art).
// Loader, segmented control and checklist follow affectUI's free
// components (MIT, see affectui-LICENSE.txt), rewritten without React.
const $ = (s, r = document) => r.querySelector(s), $$ = (s, r = document) => [...r.querySelectorAll(s)];
const still = matchMedia('(prefers-reduced-motion: reduce)');
const store = { get(k) { try { return localStorage.getItem(k); } catch { return null; } }, set(k, v) { try { localStorage.setItem(k, v); } catch { /* private mode */ } } };
const clamp = (n) => Math.max(0, Math.min(1, n));
document.documentElement.classList.add('js');

// Scroll: navigation pill, window size, step progress
// The tiles keep off all the words on the page itself. Those on cards don't need it: cards stand in front.
// The names of the three steps move while the page scrolls, so they bring their own white (style.css)
const words = $$('h1, h2, h3, p, small, summary, .pill, .ledger li svg, .ledger li span, .belt, footer a, footer span').filter((e) => !e.closest('.nav, .rail, .scene, .beam, aside, .track, .send'));
eruTiles($('#tiles'), () => words, { sections: [['.apps', 'dark'], ['.paper', 'paper'], ['footer', 'blue']].map(([s, ink]) => [$(s), ink]) });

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
