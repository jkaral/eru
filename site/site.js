// eru's website. Everything on the page reads fine without this file; it adds
// the blocks, the questions to try and the setup checklist.
// Segmented control and checklist follow affectUI's free
// components (MIT, see affectui-LICENSE.txt), rewritten without React.
const $ = (s, r = document) => r.querySelector(s), $$ = (s, r = document) => [...r.querySelectorAll(s)];
const still = matchMedia('(prefers-reduced-motion: reduce)');
const store = { get(k) { try { return localStorage.getItem(k); } catch { return null; } }, set(k, v) { try { localStorage.setItem(k, v); } catch { /* private mode */ } } };
const clamp = (n) => Math.max(0, Math.min(1, n));
document.documentElement.classList.add('js');

// Scroll: the bar turns to glass once the page moves
const hero = $('#top');
let queued = false;
function onScroll() { queued = false; $('#nav').classList.toggle('stuck', scrollY > 24); }
const soon = () => { if (!queued) { queued = true; requestAnimationFrame(onScroll); } };
addEventListener('scroll', soon, { passive: true });
addEventListener('resize', soon);

// The two rows of logos: repeat each until it is wider than the screen, then let it run
if (!still.matches) $$('.belt').forEach((b) => {
  const one = b.firstElementChild;
  for (let i = 0; i < 3; i++) { const more = one.cloneNode(true); more.setAttribute('aria-hidden', 'true'); b.append(more); }
  b.classList.add('go');
});

// Which computer
const seg = $('#seg'), radios = $$('button', seg);
function setOs(os, focus) {
  radios.forEach((b, i) => { const on = b.dataset.os === os; b.setAttribute('aria-checked', on); b.tabIndex = on ? 0 : -1; if (on) { seg.style.setProperty('--i', i); if (focus) b.focus(); } });
  $$('[data-for]').forEach((el) => el.classList.toggle('on', el.dataset.for === os));
}
// The big buttons name this computer. They fetch the file and go to the steps, so nobody is left with only a download
const NAMES = { win: 'Windows', mac: 'Mac', linux: 'Linux' };
function offer(os) {
  $$('[data-os-name]').forEach((e) => { e.textContent = `for ${NAMES[os]}`; });
  $('[data-others]').textContent = Object.keys(NAMES).filter((n) => n !== os).map((n) => NAMES[n]).join(' and ');
  $$('[data-get]').forEach((a) => { a.href = $(`[data-for=${os}] [data-dl]`).href; a.onclick = () => { setOs(os); $('#download').scrollIntoView(); }; });
}
radios.forEach((b, i) => {
  b.onclick = () => setOs(b.dataset.os);
  b.onkeydown = (e) => { const d = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]; if (d) { e.preventDefault(); setOs(radios[(i + d + 3) % 3].dataset.os, true); } };
});
const agent = navigator.userAgent;
const mine = /Mac|iPhone|iPad/.test(agent) ? 'mac' : /Linux|X11/.test(agent) && !/Android/.test(agent) ? 'linux' : 'win';
setOs(mine);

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
} else offer(mine);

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

setOs($('[aria-checked=true]', seg).dataset.os); track(); onScroll();

// Questions to try. eru opens the page and marks the place; the answer appears a few letters at a time; with less motion it's simply there
const asks = $$('#qs button');
let typing;
asks.forEach((b) => (b.onclick = () => {
  clearInterval(typing);
  asks.forEach((o) => o.setAttribute('aria-pressed', o === b));
  $('.me').textContent = b.textContent;
  const [y, ...marks] = b.dataset.mark.split('|'), sheet = $('.sheet');
  sheet.style.setProperty('--y', y);
  sheet.replaceChildren($('img', sheet), ...marks.map((m, k) => {
    const i = document.createElement('i');
    m.split(',').forEach((v, n) => i.style.setProperty(['--x', '--t', '--w', '--h'][n], v));
    i.style.animationDelay = `${.5 + k * .35}s`;
    return i;
  }));
  const to = $('.ai'), text = b.dataset.a;
  let n = still.matches ? text.length : 0;
  const step = () => { n += 3; to.textContent = text.slice(0, n); if (n >= text.length) clearInterval(typing); };
  to.setAttribute('aria-busy', 'true'); typing = setInterval(step, 24); step();
  setTimeout(() => to.removeAttribute('aria-busy'), text.length * 8 + 60);
}));

// ---- The blocks ----
Blocks.logo($('.brand svg'));
// The cell stands where the page keeps a place for it, so it never gets under the words
const place = (el, canvas, px) => { const a = el.getBoundingClientRect(), b = canvas.getBoundingClientRect(); return [(a.left - b.left) / px, (a.top - b.top) / px, a.width / px, a.height / px]; };
const roof = $('canvas', hero), small = () => innerWidth <= 1180;
const grounds = [
  [hero, Blocks.field(roof, { rise: true, cell: () => (small() ? Math.min(9, (innerWidth - 32) / 63) : 10), paint(c, w, h, px) { const [x, y, a, b] = place($('.cell'), roof, px); Blocks.cell(c, Math.round(x + (small() ? (a - 61) / 2 : 0)), Math.round(y + (b - 39) / 2)); } })],
  [$('.patch .ground'), Blocks.field($('.patch canvas'), { cell: () => 11, paint: (c) => Blocks.stamp(c, 'e', 4, 5) })],
  // One letter on each side of the title, as big as the space beside it allows
  [$('.end'), Blocks.field($('.end canvas'), { wave: true, cell: () => (small() ? 7 : Math.min(10, (innerWidth / 2 - 265) / 38)), paint(c, w, h, px) { if (small()) return; const side = w / 2 - 265 / px, x = Math.round((side - 34) / 2); for (const left of [x, Math.round(w - side) + x]) Blocks.stamp(c, 'e', left, Math.round(h / 2) - 15, 2); } })],
];
// A press drops a wave where it lands
grounds.forEach(([part, field]) => field && part.addEventListener('pointerdown', (e) => { const b = $('canvas', part).getBoundingClientRect(); field.drop(e.clientX - b.left, e.clientY - b.top); }));
