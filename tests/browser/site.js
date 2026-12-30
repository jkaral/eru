// Opens every page of the website on a computer and on a phone, and follows its links.
// Usage: node tests/browser/site.js
const http = require('http'), fs = require('fs'), path = require('path');
const { start, open, fits, problem, report } = require('./watch');

const root = path.resolve(__dirname, '../../site');
const TYPES = { html: 'text/html', js: 'text/javascript', css: 'text/css', svg: 'image/svg+xml', webp: 'image/webp', png: 'image/png', mp4: 'video/mp4', woff2: 'font/woff2' };
// Where GitHub Pages puts a file: under /eru/, and 404.html for every address that doesn't exist.
function find(address) {
  const name = decodeURIComponent(address.split(/[?#]/)[0]);
  if (!name.startsWith('/eru/')) return;
  const file = path.join(root, name.slice(5) || 'index.html');
  return file.startsWith(root + path.sep) && fs.existsSync(file) && fs.statSync(file).isFile() ? file : undefined;
}
const server = http.createServer((req, res) => {
  const file = find(req.url), shown = file || path.join(root, '404.html');
  res.writeHead(file ? 200 : 404, { 'Content-Type': TYPES[path.extname(shown).slice(1)] || 'text/plain' });
  fs.createReadStream(shown).pipe(res);
});

const PAGES = { ...Object.fromEntries(fs.readdirSync(root).filter((f) => f.endsWith('.html') && f !== '404.html').map((f) => [f, f === 'index.html' ? '' : f])), '404.html': 'no/such/page' };
const SCREENS = {
  computer: { viewport: { width: 1280, height: 800 } },
  wide: { viewport: { width: 1920, height: 1000 } },
  phone: { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, reducedMotion: 'reduce', userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1' },
};

// The test turns the clock itself, so it doesn't matter how fast this computer draws.
async function clocked(browser, home, name) {
  const page = await open(browser, home, name, SCREENS.computer);
  await page.addInitScript(() => {
    let waiting = [], now = 0, last = 0;
    performance.now = () => now;
    window.requestAnimationFrame = (f) => { waiting.push([++last, f]); return last; };
    window.cancelAnimationFrame = (id) => { waiting = waiting.filter((w) => w[0] !== id); };
    window.turn = (ms, times = 1) => { while (times--) { now += ms; const due = waiting; waiting = []; due.forEach((w) => w[1](now)); } };
  });
  return page;
}
// Where a part is. Playwright's own way first waits for frames, which a page behind another one, or one whose clock is stopped, may never get.
const place = (page, part) => page.locator(part).evaluate((e) => { const { x, y, width, height } = e.getBoundingClientRect(); return { x, y, width, height }; });
// A picture of one part.
const look = async (page, part) => page.screenshot({ clip: await place(page, part) });
async function show(page, part) {
  await page.locator(part).evaluate((e) => e.scrollIntoView({ block: 'center', behavior: 'instant' }));
  await page.evaluate((part) => new Promise((done) => new IntersectionObserver(([e], o) => { if (e.isIntersecting) { o.disconnect(); setTimeout(done, 100); } }).observe(document.querySelector(`${part} canvas`))), part);
}

// Blocks pop up around the cursor and where someone presses, and all lie down again.
async function popcorn(browser, home) {
  const page = await clocked(browser, home, 'the popping blocks'), part = '.patch .ground';
  const turn = (ms, times) => page.evaluate(([ms, times]) => window.turn(ms, times), [ms, times]);
  for (const reducedMotion of ['no-preference', 'reduce']) {
    const calm = reducedMotion === 'reduce';
    await page.emulateMedia({ reducedMotion });
    await page.mouse.move(0, 0);
    await page.goto(`${home}/eru/`);
    await show(page, part);
    await turn(40, 5);
    const rest = await look(page, part), box = await place(page, part), x = box.x + box.width * .8, y = box.y + box.height / 2;
    await page.mouse.move(x, y);
    await turn(40, 8);
    if (rest.equals(await look(page, part)) !== calm) problem(calm ? 'blocks pop up although motion is turned off' : 'no blocks pop up around the cursor');
    await turn(40, 60);
    if (!rest.equals(await look(page, part))) problem('the blocks around the cursor don\'t lie down again');
    await page.mouse.down(); await page.mouse.up();
    await turn(40, 8);
    if (rest.equals(await look(page, part)) !== calm) problem(calm ? 'a press moves the blocks although motion is turned off' : 'a press makes no blocks pop up');
    await turn(40, 40);
    if (!rest.equals(await look(page, part))) problem('the blocks don\'t lie down again after a press');
  }
}

// Waves run through the two big letters at the end.
async function waves(browser, home) {
  const page = await clocked(browser, home, 'the big letters');
  await page.goto(`${home}/eru/`);
  await show(page, '.end');
  const moves = async () => { const one = await look(page, '.end'); await page.evaluate(() => turn(100, 6)); return !one.equals(await look(page, '.end')); };
  await page.evaluate(() => turn(100, 3));
  if (!await moves()) problem('the big letters stand still');
  await page.evaluate(() => turn(600, 8));
  if (await moves()) problem('the big letters keep moving on a computer that is too slow for them');
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.reload();
  await page.locator('.end').evaluate((e) => e.scrollIntoView({ block: 'center', behavior: 'instant' }));
  await page.waitForTimeout(300);
  await page.evaluate(() => turn(100, 3)); // draws them the first time
  if (await moves()) problem('the big letters move although motion is turned off');
  await page.context().close();
}

(async () => {
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  const home = `http://127.0.0.1:${server.address().port}`, browser = await start(), links = new Map();
  try {
    await Promise.all(Object.entries(PAGES).flatMap(([file, address]) => Object.entries(SCREENS).map(async ([screen, options]) => {
      const name = `${file} on a ${screen}`, page = await open(browser, home, name, options);
      await page.goto(`${home}/eru/${address}`);
      // Pictures further down load when they come near.
      await page.evaluate(async () => {
        for (let y = 0; y < document.body.scrollHeight; y += innerHeight) { scrollTo(0, y); await new Promise((r) => setTimeout(r, 60)); }
      });
      // A busy computer can be past one before it starts to load, so go back to it.
      await page.waitForFunction(() => { const late = [...document.images].find((i) => !i.complete && i.getClientRects().length); late?.scrollIntoView({ behavior: 'instant', block: 'center' }); return !late; }, null, { polling: 100 });
      await fits(page, name);
      // The logo moves on every page, but not for people who ask their computer for less motion.
      const logo = () => page.evaluate(() => document.querySelector('.brand canvas')?.toDataURL()), first = await logo();
      if (options.reducedMotion ? first || !await page.locator('.brand svg').isVisible() : !first) problem(`${name}: the logo is missing, or moves when it shouldn't`);
      else if (first) await page.waitForFunction((f) => document.querySelector('.brand canvas').toDataURL() !== f, first, { timeout: 5000 }).catch(() => problem(`${name}: the logo stands still`));
      if (options.reducedMotion && await page.evaluate(() => document.getAnimations().filter((a) => a.playState === 'running').length)) problem(`${name}: something moves although motion is turned off`);
      // The top of the home page: the blocks are there, and the brain stays clear of the words and buttons. Then try the parts people can press.
      if (file === 'index.html') {
        await page.evaluate(() => scrollTo({ top: 0, behavior: 'instant' }));
        // The glass bar is there before anyone scrolls
        if (await page.locator('.nav > div').evaluate((e) => { const c = getComputedStyle(e); return c.backdropFilter === 'none' || c.boxShadow === 'none'; })) problem(`${name}: the glass bar is missing at the top`);
        if (await page.evaluate(() => [...document.querySelectorAll('.ground > canvas')].filter((c) => c.width === c.clientWidth && c.height === c.clientHeight).length) !== 3) problem(`${name}: a ground has no blocks`);
        const hit = await page.evaluate(() => { const box = (s) => document.querySelector(s).getBoundingClientRect(), words = document.createRange(), c = box('.brain'); words.selectNodeContents(document.querySelector('.hero h1')); return [...words.getClientRects(), box('.lead'), box('.cta')].some((a) => a.left < c.right && c.left < a.right && a.top < c.bottom && c.top < a.bottom) || c.bottom > box('.win').top; });
        if (hit) problem(`${name}: the brain covers the words or the window`);
        if (await page.evaluate(() => [...document.querySelectorAll('.bars i')].filter((i) => parseFloat(getComputedStyle(i, '::before').width) >= 60).length) !== 8) problem(`${name}: the bars are missing`);
        await page.locator('#qs button').nth(1).click();
        await page.waitForFunction(() => document.querySelector('.ai').textContent.endsWith('on this page.') && document.querySelectorAll('.sheet i').length === 2, null, { timeout: 5000 }).catch(() => problem(`${name}: a question gets no answer, or its place isn't marked`));
        const get = await page.locator('.hero [data-get]').getAttribute('href');
        if (options.isMobile ? get !== '#download' : !get.includes('/releases/latest/download/')) problem(`${name}: the first button leads to ${get}`);
        await page.locator('#seg [data-os=mac]').click();
        if (!await page.locator('a[href$="eru-macos.dmg"]').isVisible() || await page.locator('a[href$="eru-windows-setup.exe"]').isVisible()) problem(`${name}: choosing Mac doesn't show the Mac download`);
        await page.locator('#s1').click();
        if (await page.textContent('#n') !== '1') problem(`${name}: the checklist doesn't count`);
      }
      for (const src of await page.evaluate(() => [...document.images].filter((i) => i.complete && !i.naturalWidth).map((i) => i.src))) problem(`${name}: the picture ${src} doesn't show`);
      for (const link of await page.evaluate(() => [...document.querySelectorAll('a[href]:not([href^="#"])')].map((a) => a.href))) links.set(link, file);
      for (const id of await page.evaluate(() => [...document.querySelectorAll('a[href^="#"]')].map((a) => a.hash.slice(1)).filter((id) => id && !document.getElementById(id)))) problem(`${name}: the link #${id} goes nowhere`);
      // Its blocks and logo would keep moving, and a slow computer has no time left for the pages after it
      await page.context().close();
    })));
    // One after the other: a page behind another one may get no frames
    await waves(browser, home);
    await popcorn(browser, home);
  } finally {
    await browser.close();
    server.close();
  }

  const release = fs.readFileSync(path.resolve(root, '../.github/workflows/release.yml'), 'utf8');
  let downloads = 0;
  for (const [link, file] of links) {
    const url = new URL(link.replace('https://jkaral.github.io', home));
    if (url.origin === home) {
      const to = find(url.pathname);
      if (!to) problem(`${file}: the link ${url.pathname} goes nowhere`);
      else if (url.hash && to.endsWith('.html') && !fs.readFileSync(to, 'utf8').includes(`id="${url.hash.slice(1)}"`)) problem(`${file}: the link ${url.pathname}${url.hash} goes nowhere`);
    }
    // The buttons work only for files that a release makes, by exactly that name.
    const wanted = link.match(/\/releases\/latest\/download\/(.+)$/)?.[1];
    if (wanted && ++downloads && !release.includes(`name: ${wanted}\n`)) problem(`${file}: offers ${wanted}, but release.yml doesn't make it`);
  }
  if (!downloads) problem('index.html: no download buttons found');
  report('The website works');
})().catch((e) => { problem(e.message); report('The website works'); });
