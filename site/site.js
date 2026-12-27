// eru's website. Everything on the page reads fine without this file; it adds
// the knitting, the questions to try and the setup checklist.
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

// ---- The knitting ----
// The titles are knitted in, so they break into lines by counting stitches. Everything else on the fabric is placed by
// where the page puts it: the bands start above the window at any size.
(document.fonts?.load(Knit.FONT) ?? Promise.resolve()).then(() => {
  const W = Knit.WOOL, cell = () => (innerWidth > 1000 ? 7 : innerWidth > 560 ? 6 : (innerWidth - 48) / 84), HIGH = 17;
  function knit(section, ink, centre, paint, grow) {
    const canvas = $('canvas', section), title = $('[data-knit]', section), text = title.textContent.trim();
    let rows = [];
    // Room for the title, in whole stitches
    const measure = () => { const s = cell(), box = getComputedStyle(title.parentElement); rows = Knit.lines(text, Math.min(centre ? 105 : 999, Math.floor((title.parentElement.clientWidth - parseFloat(box.paddingLeft) * 2) / s))); title.style.height = `${Math.ceil((rows.length * HIGH - 1) * s * Knit.TALL)}px`; };
    section.classList.add('knitted'); measure();
    const made = Knit.fabric(canvas, { cell, grow, paint(c, w, h, s) {
      const top = canvas.getBoundingClientRect().top, row = (px) => Math.round(px / s / Knit.TALL), left = Math.round(parseFloat(getComputedStyle(title.parentElement).paddingLeft) / s);
      paint(c, w, h, (el) => row(el.getBoundingClientRect().top - top));
      const y = row(title.getBoundingClientRect().top - top) + 11;
      rows.forEach((line, i) => Knit.write(c, line, centre ? Math.round((w - Knit.measure(line)) / 2) : left, y + i * HIGH, ink));
    } });
    if (!made) { section.classList.remove('knitted'); title.style.height = ''; return; }
    addEventListener('resize', () => { measure(); made.redraw(); });
  }
  knit(hero, W.white, false, (c, w, h, row) => {
    Knit.dot(c, 0, 0, w, h, W.night);
    const y = Knit.border(c, row($('.win')) - (innerWidth > 820 ? 21 : 18), W.night);
    for (let j = y + 1; j < h; j += 4) Knit.band(c, j, 'fleck', W.white, W.night);
  }, true);
  knit($('.end'), W.night, true, (c, w, h) => {
    Knit.dot(c, 0, 0, w, h, W.orange);
    for (const y of [8, h - 21]) Knit.band(c, y, 'leaf', W.night, W.orange, W.yellow);
    for (const y of [23, h - 24]) Knit.dot(c, 0, y, w, 1, W.white);
    Knit.dot(c, 0, 0, w, 1, W.night); Knit.band(c, 1, 'dot', W.night, W.orange); Knit.band(c, h - 6, 'zig', W.night, W.orange); Knit.dot(c, 0, h - 1, w, 1, W.night);
  });
  // Pieces that lie still
  const lay = (canvas, piece) => { canvas.width = piece.width; canvas.height = piece.height; canvas.getContext('2d').drawImage(piece, 0, 0); };
  lay($('#patch'), Knit.patch(28, 33, 18, (c, w, h) => { Knit.dot(c, 0, 0, w, h, W.orange); Knit.e(c, 6, 9, W.white); }));
  $$('.bars').forEach((list) => $$('i', list).forEach((i) => {
    const canvas = document.createElement('canvas'), n = +i.style.getPropertyValue('--n') / list.dataset.most;
    lay(canvas, Knit.patch(40, 6, 12, (c, w, h) => { Knit.dot(c, 0, 0, w, h, W.pink); for (let y = 0; y < h; y++) Knit.dot(c, 0, y, Math.round(n * w), 1, (y >> 1) % 2 ? W.yellow : W.blue); }));
    canvas.setAttribute('aria-hidden', 'true'); i.style.background = 'none'; i.append(canvas);
  }));
});
