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
  phone: { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, reducedMotion: 'reduce' },
};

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
      await page.waitForLoadState('networkidle');
      await fits(page, name);
      // The logo is a picture that stands still, on every page.
      if (await page.evaluate(() => !document.querySelector('.brand svg') || document.querySelector('.brand').getAnimations({ subtree: true }).length)) problem(`${name}: the logo is missing or moves`);
      if (options.reducedMotion && await page.evaluate(() => document.getAnimations().filter((a) => a.playState === 'running').length)) problem(`${name}: something moves although motion is turned off`);
      // The top of the home page: the words stand on the wall, never over the books. Then try the parts people can press.
      if (file === 'index.html') {
        await page.evaluate(() => scrollTo({ top: 0, behavior: 'instant' }));
        await page.waitForTimeout(300);
        const over = await page.evaluate(() => { const img = document.querySelector('.hero img').getBoundingClientRect(), title = document.querySelector('h1').getBoundingClientRect(); return innerWidth > 820 ? title.bottom > img.bottom - img.width * .285 : title.top < img.bottom; });
        if (over) problem(`${name}: the title runs into the books`);
        // The word "eru" moves and the notebook gets read, but only for people who don't mind motion.
        const moving = () => page.evaluate(() => document.querySelector('.eru canvas')?.toDataURL());
        const word = await moving();
        if (options.reducedMotion) {
          if (word || await page.locator('.reading').count()) problem(`${name}: the word or the notebook moves although motion is turned off`);
          if (!await page.getByText('the thylakoids sit in stacks').isVisible()) problem(`${name}: the notebook has no answer`);
        } else {
          await page.waitForFunction((w) => document.querySelector('.eru canvas').toDataURL() !== w, word, { timeout: 5000 }).catch(() => problem(`${name}: the word eru stands still`));
          await page.locator('.book').scrollIntoViewIfNeeded();
          await page.waitForFunction(() => document.querySelector('.said') && document.querySelector('.marker path'), null, { timeout: 20000 }).catch(() => problem(`${name}: the notebook doesn't answer`));
        }
        await page.locator('#seg [data-os=mac]').click();
        if (!await page.locator('a[href$="eru-macos.dmg"]').isVisible() || await page.locator('a[href$="eru-windows-setup.exe"]').isVisible()) problem(`${name}: choosing Mac doesn't show the Mac download`);
        await page.locator('#s1').click();
        if (await page.textContent('#n') !== '1') problem(`${name}: the checklist doesn't count`);
      }
      for (const src of await page.evaluate(() => [...document.images].filter((i) => i.complete && !i.naturalWidth).map((i) => i.src))) problem(`${name}: the picture ${src} doesn't show`);
      for (const link of await page.evaluate(() => [...document.querySelectorAll('a[href]:not([href^="#"])')].map((a) => a.href))) links.set(link, file);
      for (const id of await page.evaluate(() => [...document.querySelectorAll('a[href^="#"]')].map((a) => a.hash.slice(1)).filter((id) => id && !document.getElementById(id)))) problem(`${name}: the link #${id} goes nowhere`);
    })));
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
