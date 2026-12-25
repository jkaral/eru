// eru's website. Everything on the page reads fine without this file; it adds
// the travelling window, typing, the connection beams and the setup checklist.
// Loader, segmented control, checklist and beams follow affectUI's free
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
  onScroll(); beams(); arrows();
}

// Questions typing themselves
const asks = [['What did I study this week, and what haven’t I reviewed in a while?', 'All your notebooks'], ['Explain red-black trees, starting from the parts I struggled with.', 'Algorithms, page 12'], ['Which formula did I write down for work done by a force?', 'Physics, page 7']];
let ask = 0, seen = false;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const ready = async () => { while (!seen || document.hidden || still.matches) await wait(400); };
(async () => {
  for (;;) {
    await wait(3200); await ready();
    ask = (ask + 1) % asks.length;
    const [q, src] = asks[ask];
    $('#src').textContent = src;
    for (let i = 1; i <= q.length; i++) { $('#type').textContent = q.slice(0, i); await wait(34); }
  }
})();
new IntersectionObserver(([e]) => { seen = e.isIntersecting; }).observe($('.ask'));

// One button stops the headline and the logos. The headline stops on a whole line.
let held = false;
const hold = $('#hold');
hold.hidden = still.matches;
hold.onclick = () => {
  held = !held;
  $('.cover').classList.toggle('held', held);
  hold.setAttribute('aria-label', held ? 'Play the moving headline and logos' : 'Pause the moving headline and logos');
  if (held) $('#when').className = '';
};

// "For exam week" runs through other times to use eru, from everyday to serious.
// Screen readers and anyone who asked for less motion get the one line in the page.
const whens = ['For a quick look', 'For homework', 'For quiz day', 'For lab reports', 'For term papers', 'For midterms', 'For exam week'], when = $('#when');
if (!still.matches) (async () => {
  let shown = false;
  const go = async () => { while (!shown || held || document.hidden) await wait(300); };
  new IntersectionObserver(([e]) => { shown = e.isIntersecting; }).observe(when);
  when.setAttribute('role', 'img'); when.setAttribute('aria-label', 'For homework, quizzes, term papers and exam week');
  for (let i = 0; ; i = (i + 1) % whens.length) {
    when.textContent = whens[i]; when.className = 'in';
    await wait(1700); await go();
    when.className = 'cut'; await wait(800); await go();
    when.className = 'cut out'; await wait(260); await go();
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

// Question cards
const cards = $('#cards'), step = () => cards.children[1].offsetLeft - cards.children[0].offsetLeft;
const arrows = () => { const [a, b] = $$('.arrows button'); a.disabled = cards.scrollLeft < 8; b.disabled = cards.lastElementChild.getBoundingClientRect().right <= cards.clientWidth + 8; };
const move = (d) => cards.scrollBy({ left: d * step(), behavior: still.matches ? 'auto' : 'smooth' });
$$('.arrows button').forEach((b) => (b.onclick = () => move(+b.dataset.d)));
cards.addEventListener('scroll', arrows, { passive: true });
cards.addEventListener('keydown', (e) => { const d = { ArrowLeft: -1, ArrowRight: 1 }[e.key]; if (d) { e.preventDefault(); move(d); } });

// Beams are drawn from where the tiles really are
function beams() {
  const box = $('#beam'), svg = $('svg', box), o = box.getBoundingClientRect(), up = innerWidth <= 560;
  const at = (el) => { const r = el.getBoundingClientRect(); return { l: r.left - o.left, r: r.right - o.left, t: r.top - o.top, b: r.bottom - o.top, x: r.left - o.left + r.width / 2, y: r.top - o.top + r.height / 2 }; };
  const m = at($('.mark', box));
  svg.innerHTML = $$('ul', box).map((ul, side) => $$('li', ul).filter((li) => li.offsetWidth).map((li, i) => {
    const t = at(li); let d;
    if (up) { const [a, b] = side ? [{ x: m.x, y: m.b }, { x: t.x, y: t.t }] : [{ x: t.x, y: t.b }, { x: m.x, y: m.t }]; const h = (a.y + b.y) / 2; d = `M${a.x} ${a.y}C${a.x} ${h} ${b.x} ${h} ${b.x} ${b.y}`; }
    else { const [a, b] = side ? [{ x: m.r, y: m.y }, { x: t.l, y: t.y }] : [{ x: t.r, y: t.y }, { x: m.l, y: m.y }]; const h = (a.x + b.x) / 2; d = `M${a.x} ${a.y}C${h} ${a.y} ${h} ${b.y} ${b.x} ${b.y}`; }
    return `<path d="${d}"/><path class="go" d="${d}" style="animation-delay:${side * 1.1 + i * .35}s"/>`;
  }).join('')).join('');
}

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
  $('#yay').textContent = done.size === boxes.length ? 'All set. Go ask your notes something.' : '';
  store.set('eru-setup', [...done].join(','));
}
boxes.forEach((b) => (b.onclick = () => { done.has(b.id) ? done.delete(b.id) : done.add(b.id); track(); }));

setOs($('[aria-checked=true]', seg).dataset.os); track(); arrows(); place();
addEventListener('resize', place);
document.fonts?.ready.then(place);
